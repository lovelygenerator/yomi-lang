//! Line parsing: top-level declarations of a module (import, identity, variables, labels, types).

use super::*;

impl<'a> Parser<'a> {
    pub(super) fn parse_module(&mut self) {
        while self.i < self.lines.len() {
            let raw = self.lines[self.i];
            let no = self.i as u32 + 1;
            self.i += 1;
            let mut off = indent_len(raw);
            let t = &raw[off..];
            if t.is_empty() || t.starts_with("//") {
                continue;
            }
            let private = private_prefix(t).map(|n| {
                let at = Line::new(raw, no).pos(off);
                off += n;
                at
            });
            let t = &raw[off..];
            let word = first_word(t);
            if let Some(at) = private {
                match declared_name(t) {
                    Some(name) => self.out.privates.push((name, at)),
                    None => {
                        self.push(PErr {
                            code: DiagCode::PrivateNotAllowed,
                            args: vec![("what", DiagArg::Str(word.to_string()))],
                            pos: at,
                        });
                        // `import` is still read (so that its uses are not reported again)
                        if word != "import" {
                            continue;
                        }
                    }
                }
            }
            let constant = is_const_decl(t);
            let joined = if matches!(word, "save" | "persistent") || constant {
                match self.join_statement(raw, no, off, off) {
                    Ok(j) => j,
                    Err(e) => {
                        self.push(e);
                        continue;
                    }
                }
            } else {
                None
            };
            let line = match &joined {
                Some(j) => Line::joined(&j.text, no, j.segs.clone()).with_blocks(&j.blocks),
                None => Line::new(raw, no),
            };
            let res: PResult<()> = match word {
                _ if constant => {
                    self.seen_decl = true;
                    self.parse_const(&line, off)
                }
                "import" => self.parse_import(&line, off),
                "save" | "persistent" => {
                    self.seen_decl = true;
                    self.parse_var_decl(&line, off, word == "persistent")
                }
                "label" | "fn" => {
                    self.seen_decl = true;
                    self.parse_label(&line, off, word == "fn")
                }
                "identity" => {
                    self.seen_decl = true;
                    self.parse_identity(&line, off)
                }
                "enum" | "struct" => {
                    self.seen_decl = true;
                    self.parse_type_decl(&line, off, word == "enum")
                }
                "trait" => {
                    self.seen_decl = true;
                    self.parse_trait(&line, off)
                }
                "impl" => {
                    self.seen_decl = true;
                    self.parse_impl(&line, off)
                }
                _ if t.starts_with('}') => err(DiagCode::UnexpectedClose, vec![], line.pos(off)),
                _ => {
                    if starts_block(word) && opens_block(raw) {
                        self.skip_block();
                    }
                    err(DiagCode::StatementOutsideLabel, vec![], line.pos(off))
                }
            };
            if let Err(e) = res {
                self.push(e);
            }
        }
    }

    pub(super) fn parse_import(&mut self, line: &Line<'_>, off: usize) -> PResult<()> {
        let pos = line.pos(off);
        let mut ep = ExprParser::new(line, off + "import".len());
        let mut items = Vec::new();
        parse_import_tree(&mut ep, &mut Vec::new(), &mut items, 0)?;
        ep.expect_end()?;
        self.out.imports.extend(items);
        if self.seen_decl {
            return err(DiagCode::ImportNotFirst, vec![], pos);
        }
        Ok(())
    }

    pub(super) fn parse_identity(&mut self, line: &Line<'_>, off: usize) -> PResult<()> {
        let mut ep = ExprParser::new(line, off + "identity".len());
        let (name, pos) = ep.expect_name()?;
        ep.expect_char('=')?;
        ep.skip_ws()?;
        let value_pos = ep.here();
        let value = ep.parse_expr()?;
        ep.expect_end()?;
        // The display name is a string literal (without `${expr}`)
        let (display, display_parts, display_at) = match value {
            Expr::Str(parts, at) if parts.iter().all(|p| matches!(p, StrPart::Text(..))) => (
                parts
                    .iter()
                    .filter_map(|p| match p {
                        StrPart::Text(t, ..) => Some(t.as_str()),
                        StrPart::Interp(..) => None,
                    })
                    .collect::<String>(),
                parts,
                at,
            ),
            _ => return err(DiagCode::NotConstant, vec![], value_pos),
        };
        self.out.identities.push(IdentityDecl {
            name,
            display,
            pos,
            display_parts,
            display_at,
        });
        Ok(())
    }

    /// `const name: type = constant expression` (the type can be omitted).
    pub(super) fn parse_const(&mut self, line: &Line<'_>, off: usize) -> PResult<()> {
        let mut ep = ExprParser::new(line, off + "const".len());
        let (name, pos) = ep.expect_name()?;
        let rest = (|| {
            ep.skip_ws()?;
            let ty = if ep.peek() == Some(':') {
                ep.bump();
                Some(ep.parse_type_name()?)
            } else {
                None
            };
            ep.expect_char('=')?;
            let value = ep.parse_expr()?;
            ep.expect_end()?;
            Ok((ty, value))
        })();
        match rest {
            Ok((ty, value)) => {
                self.out.consts.push(ConstDecl {
                    name,
                    ty,
                    value,
                    pos,
                });
                Ok(())
            }
            Err(e) => {
                self.out.poisoned.insert(name);
                Err(e)
            }
        }
    }

    /// `save var name: type = constant` and `persistent var name: type = constant`.
    pub(super) fn parse_var_decl(
        &mut self,
        line: &Line<'_>,
        off: usize,
        persistent: bool,
    ) -> PResult<()> {
        let keyword = if persistent { "persistent" } else { "save" };
        let mut ep = ExprParser::new(line, off + keyword.len());
        match ep.ident()? {
            Some((w, _)) if w == "var" => {}
            Some((w, p)) => return unexpected(&w, p),
            None => return unexpected_eol(ep.here()),
        }
        let (name, pos) = ep.expect_name()?;
        let rest = (|| {
            ep.expect_char(':')?;
            let ty = ep.parse_type_name()?;
            ep.expect_char('=')?;
            let init = ep.parse_expr()?;
            ep.expect_end()?;
            Ok((ty, init))
        })();
        match rest {
            Ok((ty, init)) => {
                self.out.vars.push(VarDecl {
                    name,
                    ty,
                    init,
                    persistent,
                    pos,
                });
                Ok(())
            }
            Err(e) => {
                self.out.poisoned.insert(name);
                Err(e)
            }
        }
    }

    /// Reads `label` and `fn` declarations. A `fn` requires the `( )` of parameters (`fn name() { ... }`).
    pub(super) fn parse_label(&mut self, line: &Line<'_>, off: usize, is_fn: bool) -> PResult<()> {
        let keyword = if is_fn { "fn" } else { "label" };
        let mut ep = ExprParser::new(line, off + keyword.len());
        let (name, pos) = match ep.expect_name() {
            Ok(v) => v,
            Err(e) => {
                if opens_block(line.text) {
                    self.skip_block();
                }
                return Err(e);
            }
        };
        let header = (|| {
            let mut params = Vec::new();
            let mut type_params = Vec::new();
            let mut ret = None;
            ep.skip_ws()?;
            if is_fn && ep.peek() == Some('<') {
                type_params = parse_type_params(&mut ep)?;
            }
            if is_fn {
                ep.expect_char('(')?;
            }
            if is_fn || ep.peek() == Some('(') {
                if !is_fn {
                    ep.bump();
                }
                params = parse_params(&mut ep)?;
                ep.skip_ws()?;
                if ep.rest().starts_with("->") {
                    ep.pos += 2;
                    ret = Some(parse_type(&mut ep)?);
                }
            }
            ep.expect_char('{')?;
            Ok((type_params, params, ret))
        })();
        let (type_params, params, ret) = match header {
            Ok(h) => h,
            Err(e) => {
                self.out.poisoned.insert(name);
                if opens_block(line.text) {
                    self.skip_block();
                }
                return Err(e);
            }
        };
        // Even if characters follow `{`, the body is read (so errors do not cascade).
        if let Err(e) = ep.expect_end() {
            self.push(e);
        }
        let (body, close) = self.parse_block(pos);
        if let Some(c) = close {
            self.check_tail(c);
        }
        let decl = LabelDecl {
            name,
            type_params,
            params,
            ret,
            body,
            pos,
        };
        if is_fn {
            self.out.fns.push(decl);
        } else {
            self.out.labels.push(decl);
        }
        Ok(())
    }

    /// Reads `trait Name {` and its methods up to the matching `}`.
    pub(super) fn parse_trait(&mut self, line: &Line<'_>, off: usize) -> PResult<()> {
        let mut ep = ExprParser::new(line, off + "trait".len());
        let head = (|| {
            let n = ep.expect_name()?;
            ep.expect_char('{')?;
            ep.expect_end()?;
            Ok(n)
        })();
        let (name, pos) = match head {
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
        let type_params = vec![TypeParamAst {
            name: "Self".to_string(),
            pos,
            constraints: vec![(Constraint::Trait(name.clone()), pos)],
        }];
        let methods = self.parse_methods(pos, &self_ty, &type_params, &name, true);
        self.out.traits.push(TraitDecl { name, pos, methods });
        Ok(())
    }

    /// Reads `impl<T: C> Trait for Type<T> {` and its methods up to the matching `}`.
    pub(super) fn parse_impl(&mut self, line: &Line<'_>, off: usize) -> PResult<()> {
        let pos = line.pos(off);
        let mut ep = ExprParser::new(line, off + "impl".len());
        let head = (|| {
            ep.skip_ws()?;
            let type_params = if ep.peek() == Some('<') {
                parse_type_params(&mut ep)?
            } else {
                Vec::new()
            };
            let (mut trait_name, trait_pos) = ep.expect_name()?;
            if ep.peek() == Some('.') {
                ep.bump();
                let (member, _) = ep.expect_name()?;
                trait_name = format!("{trait_name}.{member}");
            }
            match ep.ident()? {
                Some((w, _)) if w == "for" => {}
                Some((w, p)) => return unexpected(&w, p),
                None => return unexpected_eol(ep.here()),
            }
            let target = parse_type(&mut ep)?;
            ep.expect_char('{')?;
            ep.expect_end()?;
            Ok((type_params, trait_name, trait_pos, target))
        })();
        let (type_params, trait_name, trait_pos, target) = match head {
            Ok(h) => h,
            Err(e) => {
                if opens_block(line.text) {
                    self.skip_block();
                }
                return Err(e);
            }
        };
        let prefix = format!("{}.{trait_name}", target.name);
        let methods = self.parse_methods(pos, &target, &type_params, &prefix, false);
        self.out.impls.push(ImplDecl {
            pos,
            type_params,
            trait_name,
            trait_pos,
            target,
            methods,
        });
        Ok(())
    }

    /// Reads the methods of a `trait` or `impl` up to the closing `}`. A method with a body becomes a `fn` of the module named
    /// `prefix.method` (not an identifier, so scripts cannot name it), whose first parameter is `self: self_ty`; `Self` in
    /// the other types is replaced by `self_ty`.
    fn parse_methods(
        &mut self,
        open: Pos,
        self_ty: &TyName,
        type_params: &[TypeParamAst],
        prefix: &str,
        in_trait: bool,
    ) -> Vec<MethodAst> {
        let mut methods = Vec::new();
        while self.i < self.lines.len() {
            let raw = self.lines[self.i];
            let no = self.i as u32 + 1;
            self.i += 1;
            let off = indent_len(raw);
            let t = &raw[off..];
            if t.is_empty() || t.starts_with("//") {
                continue;
            }
            if t.starts_with('}') {
                self.check_tail(Close {
                    raw,
                    no,
                    off: off + 1,
                });
                return methods;
            }
            let line = Line::new(raw, no);
            if first_word(t) != "fn" {
                if starts_block(first_word(t)) && opens_block(raw) {
                    self.skip_block();
                }
                let e: PResult<()> = unexpected(first_word(t), line.pos(off));
                if let Err(e) = e {
                    self.push(e);
                }
                continue;
            }
            match self.parse_method(&line, off, self_ty, type_params, prefix, in_trait) {
                Ok(m) => methods.push(m),
                Err(e) => self.push(e),
            }
        }
        self.push(PErr {
            code: DiagCode::UnterminatedBlock,
            args: vec![],
            pos: open,
        });
        methods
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
            ep.expect_char('(')?;
            ep.skip_ws()?;
            let self_pos = ep.here();
            match ep.ident()? {
                Some((w, _)) if w == "self" => {}
                Some((w, p)) => return unexpected(&w, p),
                None => return unexpected_char(ep.peek(), ep.here()),
            }
            ep.skip_ws()?;
            let params = if ep.peek() == Some(',') {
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
                ret = Some(parse_type(&mut ep)?);
            }
            ep.skip_ws()?;
            let has_body = ep.peek() == Some('{');
            if has_body {
                ep.bump();
            }
            Ok((name, pos, self_pos, params, ret, has_body))
        })();
        let (name, pos, self_pos, mut params, mut ret, has_body) = match header {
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
        if let Err(e) = ep.expect_end() {
            if has_body {
                self.push(e);
            } else {
                return Err(e);
            }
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
            let (stmts, close) = self.parse_block(pos);
            if let Some(c) = close {
                self.check_tail(c);
            }
            let mut all = vec![Param {
                name: "self".to_string(),
                pos: self_pos,
                ty: TyName {
                    pos: self_pos,
                    ..self_ty.clone()
                },
                default: None,
            }];
            all.extend(params.iter().cloned());
            self.out.fns.push(LabelDecl {
                name: format!("{prefix}.{name}"),
                type_params: type_params.to_vec(),
                params: all,
                ret: ret.clone(),
                body: stmts,
                pos,
            });
            Some(self.out.fns.len() - 1)
        } else {
            None
        };
        Ok(MethodAst {
            name,
            pos,
            params,
            ret,
            body,
        })
    }

    /// Reads a `struct` / `enum` declaration (multiple lines from `{` to the matching `}` together).
    pub(super) fn parse_type_decl(
        &mut self,
        line: &Line<'_>,
        off: usize,
        is_enum: bool,
    ) -> PResult<()> {
        let kw = if is_enum { "enum" } else { "struct" };
        let mut head = ExprParser::new(line, off + kw.len());
        let (name, pos) = match head.expect_name() {
            Ok(v) => v,
            Err(e) => {
                if opens_block(line.text) {
                    self.skip_block();
                }
                return Err(e);
            }
        };
        // Join lines up to the matching `}` (without comments; one space between lines)
        let first = strip_comment(line.text).trim_end_matches([' ', '\t']);
        let mut text = first.to_string();
        let mut segs = vec![Seg {
            start: 0,
            line: line.no,
            col_base: 0,
        }];
        let mut depth: i32 = brace_balance(first);
        let opened = first.contains('{');
        while opened && depth > 0 && self.i < self.lines.len() {
            let raw = self.lines[self.i];
            let no = self.i as u32 + 1;
            self.i += 1;
            let code = strip_comment(raw);
            let stripped = code.trim_start_matches([' ', '\t']);
            text.push(' ');
            segs.push(Seg {
                start: text.len(),
                line: no,
                col_base: (code.len() - stripped.len()) as u32,
            });
            text.push_str(stripped.trim_end_matches([' ', '\t']));
            depth += brace_balance(stripped);
        }
        if opened && depth > 0 {
            self.out.poisoned.insert(name);
            return err(DiagCode::UnterminatedBlock, vec![], pos);
        }
        let jl = Line::joined(&text, line.no, segs);
        let res = (|| {
            let mut ep = ExprParser::new(&jl, off + kw.len());
            ep.expect_name()?;
            ep.skip_ws()?;
            let type_params = if ep.peek() == Some('<') {
                parse_type_params(&mut ep)?
            } else {
                Vec::new()
            };
            ep.expect_char('{')?;
            let kind = if is_enum {
                TypeDeclKind::Enum(parse_variants(&mut ep)?)
            } else {
                TypeDeclKind::Struct(parse_fields(&mut ep)?)
            };
            ep.expect_end()?;
            Ok((type_params, kind))
        })();
        match res {
            Ok((type_params, kind)) => {
                self.out.types.push(TypeDeclAst {
                    name,
                    pos,
                    type_params,
                    kind,
                });
                Ok(())
            }
            Err(e) => {
                self.out.poisoned.insert(name);
                Err(e)
            }
        }
    }
}

/// Replaces `Self` in a type name with `to`.
fn put_self(t: &mut TyName, to: &TyName) {
    if t.name == "Self" && t.args.is_empty() {
        *t = TyName {
            pos: t.pos,
            ..to.clone()
        };
        return;
    }
    t.args.iter_mut().for_each(|a| put_self(a, to));
}

/// Reads `<T, U: Ord + Key>` (at `<`) and the spaces after it.
pub(super) fn parse_type_params(ep: &mut ExprParser<'_>) -> PResult<Vec<TypeParamAst>> {
    ep.expect_char('<')?;
    let mut out = Vec::new();
    loop {
        let (name, pos) = ep.expect_name()?;
        let mut constraints = Vec::new();
        ep.skip_ws()?;
        if ep.peek() == Some(':') {
            ep.bump();
            loop {
                let (mut c, cpos) = ep.expect_name()?;
                match Constraint::from_name(&c) {
                    Some(c) => constraints.push((c, cpos)),
                    None => {
                        if ep.peek() == Some('.') {
                            ep.bump();
                            let (member, _) = ep.expect_name()?;
                            c = format!("{c}.{member}");
                        }
                        constraints.push((Constraint::Trait(c), cpos));
                    }
                }
                ep.skip_ws()?;
                if ep.peek() != Some('+') {
                    break;
                }
                ep.bump();
            }
        }
        out.push(TypeParamAst {
            name,
            pos,
            constraints,
        });
        ep.skip_ws()?;
        match ep.bump() {
            Some(',') => {}
            Some('>') => break,
            c => return unexpected_char(c, ep.here()),
        }
    }
    ep.skip_ws()?;
    Ok(out)
}

/// The maximum nesting depth of `{ }` (so deeply nested input on one line does not exhaust the stack).
const IMPORT_MAX_DEPTH: usize = 16;

/// Reads the tree of an `import`.
///
/// ```text
/// import_tree = "{" import_tree { "," import_tree } [ "," ] "}"
///             | path [ "as" identifier ]
///             | path "::" "{" import_tree { "," import_tree } [ "," ] "}" ;
/// path        = identifier { "::" identifier } ;
/// ```
///
/// `prefix` is the first part of the path already read. For each leaf (one name, including `as`), adds an `Import` to
/// `out`.
fn parse_import_tree(
    ep: &mut ExprParser<'_>,
    prefix: &mut Vec<String>,
    out: &mut Vec<Import>,
    depth: usize,
) -> PResult<()> {
    ep.skip_ws()?;
    if ep.peek() == Some('{') {
        return parse_import_group(ep, prefix, out, depth);
    }
    let base = prefix.len();
    let result = parse_import_path(ep, prefix, out, depth);
    prefix.truncate(base);
    result
}

/// Reads one path of an `import` (`a::b::c`, an `as` alias, `{…}` groups) and adds it to `out`. `prefix` is the levels so
/// far.
fn parse_import_path(
    ep: &mut ExprParser<'_>,
    prefix: &mut Vec<String>,
    out: &mut Vec<Import>,
    depth: usize,
) -> PResult<()> {
    // Attach diagnostics to the start of this item (the first word of the path)
    let mut item_pos = None;
    loop {
        let (seg, seg_pos) = ep.expect_name()?;
        let item_pos = *item_pos.get_or_insert(seg_pos);
        prefix.push(seg.clone());
        if ep.eat("::")? {
            ep.skip_ws()?;
            if ep.peek() == Some('{') {
                return parse_import_group(ep, prefix, out, depth);
            }
            continue;
        }
        // A leaf. Read `as alias` if present
        ep.skip_ws()?;
        let (local, aliased) = match ep.rest().strip_prefix("as") {
            Some(after) if !after.chars().next().is_some_and(is_ident_continue) => {
                ep.bump();
                ep.bump();
                let (alias, _) = ep.expect_name()?;
                (alias, true)
            }
            _ => (seg, false),
        };
        out.push(Import {
            path: prefix.join("::"),
            local,
            aliased,
            pos: item_pos,
        });
        return Ok(());
    }
}

/// Reads a `{…}` group of an `import` (`a::{b, c}`).
fn parse_import_group(
    ep: &mut ExprParser<'_>,
    prefix: &mut Vec<String>,
    out: &mut Vec<Import>,
    depth: usize,
) -> PResult<()> {
    if depth >= IMPORT_MAX_DEPTH {
        return unexpected_char(ep.peek(), ep.here());
    }
    ep.expect_char('{')?;
    loop {
        parse_import_tree(ep, prefix, out, depth + 1)?;
        if ep.eat(",")? {
            // A trailing comma is allowed
            ep.skip_ws()?;
            if ep.peek() == Some('}') {
                break;
            }
            continue;
        }
        break;
    }
    ep.expect_char('}')
}

/// Whether a line outside labels is a `const` declaration: the contextual word `const` followed by a name (section 1.6).
pub(crate) fn is_const_decl(t: &str) -> bool {
    t.strip_prefix("const").is_some_and(|r| {
        let r2 = r.trim_start_matches([' ', '\t']);
        r2.len() < r.len() && r2.chars().next().is_some_and(is_ident_start)
    })
}

/// The length of `private` and the spaces after it, when the line starts with `private` followed by a declaration word (or
/// `import`, which cannot be private).
pub(crate) fn private_prefix(t: &str) -> Option<usize> {
    if first_word(t) != "private" {
        return None;
    }
    let rest = &t["private".len()..];
    let after = rest.trim_start_matches([' ', '\t']);
    if after.len() == rest.len() {
        return None;
    }
    let w = first_word(after);
    let decl = matches!(
        w,
        "label"
            | "fn"
            | "save"
            | "persistent"
            | "struct"
            | "enum"
            | "trait"
            | "identity"
            | "import"
    ) || is_const_decl(after);
    decl.then_some(t.len() - after.len())
}

/// The name a declaration line declares (`None` for `import`).
fn declared_name(t: &str) -> Option<String> {
    let w = first_word(t);
    let mut rest = t[w.len()..].trim_start_matches([' ', '\t']);
    match w {
        "save" | "persistent" => {
            let v = first_word(rest);
            rest = rest[v.len()..].trim_start_matches([' ', '\t']);
        }
        "label" | "fn" | "struct" | "enum" | "trait" | "identity" | "const" => {}
        _ => return None,
    }
    let name = first_word(rest);
    (!name.is_empty()).then(|| crate::ident::normalize_name(name))
}
